//! Deliver the frozen prompt once its Markdown file is visible. Commit in order
//! on a separate thread. Never wait for Git while holding the host lock.
use super::*;
use crate::model::{Observation, Recorder};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub(in crate::host) struct Writer {
    tx: mpsc::SyncSender<Work>,
    bytes: Arc<AtomicUsize>,
    scope: Scope,
}

struct Event {
    target: Target,
    turn: String,
    at: u64,
    size: usize,
    item: Observation,
    posted: String,
    index_lock: std::path::PathBuf,
}

#[expect(
    clippy::large_enum_variant,
    reason = "bounded queues hold events inline to avoid allocating per notification"
)]
enum Work {
    Put(Event),
    #[cfg(target_os = "macos")]
    Edited(std::path::PathBuf),
    Flush(bool, mpsc::SyncSender<()>),
}

impl Writer {
    pub(in crate::host) fn start(shared: &Shared, socket: &Path, scope: Scope) -> io::Result<Self> {
        let dir = socket.parent().unwrap().canonicalize()?;
        let host = Arc::downgrade(shared);
        let (tx, rx) = mpsc::sync_channel(64);
        let bytes = Arc::new(AtomicUsize::new(0));
        let gate = scope.gate.clone();
        let worker = Self {
            tx,
            bytes: bytes.clone(),
            scope,
        };
        // Keep Git subprocesses off the path to the provider, including when
        // earlier results are still being committed. A barrier follows the
        // same two queues as the observations it orders.
        let (commits, jobs) = mpsc::sync_channel(64);
        let commits = Arc::new(commits);
        #[cfg(target_os = "macos")]
        let watch = watch::Watch::start(&dir, Arc::downgrade(&commits))?;
        let writes = bytes.clone();
        let state = host.clone();
        let root = dir.clone();
        let archives = gate.clone();
        thread::Builder::new()
            .name("conversation-files".into())
            .spawn(move || {
                let mut opened = Vec::new();
                for mut work in rx {
                    if let Work::Put(event) = &mut work {
                        let prepared = event.prepare(&mut opened, &archives, &root, &state);
                        if let Some(shared) = state.upgrade() {
                            if let Err(e) = prepared {
                                writes.fetch_sub(event.size, Ordering::Relaxed);
                                if let Observation::Submit { text, .. } = &event.item
                                    && let Ok(mut file) =
                                        File::create_new(event.target.rescue(&root))
                                {
                                    let _ = file
                                        .write_all(text.as_bytes())
                                        .and_then(|()| file.sync_all());
                                }
                                event.finish(&shared, Err(e));
                                continue;
                            }
                            if matches!(event.item, Observation::Submit { .. }) {
                                event.finish(&shared, Ok(event.source()));
                            }
                        }
                    }
                    if commits.send(work).is_err() {
                        break;
                    }
                }
            })?;
        thread::Builder::new()
            .name("conversation-git".into())
            .spawn(move || {
                #[cfg(target_os = "macos")]
                let _watch = watch;
                for work in jobs {
                    match work {
                        #[cfg(target_os = "macos")]
                        Work::Edited(root) => {
                            for a in gate
                                .lock()
                                .unwrap()
                                .iter()
                                .filter(|a| a.target.directory(&dir) == root)
                            {
                                a.edits(&dir, &host);
                            }
                        }
                        Work::Flush(finish, done) => {
                            if finish {
                                for a in gate.lock().unwrap().iter() {
                                    if a.edits(&dir, &host)
                                        && let Some(file) = &a.recording
                                        && let Some(h) = host.upgrade()
                                        && a.target
                                            .room(&h.lock().unwrap().rooms)
                                            .is_ok_and(|r| r.recording_error.is_none())
                                    {
                                        let _ = file.set_len(0);
                                    }
                                }
                            }
                            let _ = done.send(());
                            if finish {
                                break;
                            }
                        }
                        Work::Put(event) => {
                            let lock = &event.index_lock;
                            // A short-lived editor or Git lock must not stall delivery.
                            for _ in 0..100 {
                                if !lock.exists() {
                                    break;
                                }
                                thread::sleep(Duration::from_millis(20));
                            }
                            let result = {
                                let mut active = gate.lock().unwrap();
                                event
                                    .target
                                    .repository(&mut active, &dir, false)
                                    .and_then(|(repo, _)| event.publish(&repo))
                            };
                            bytes.fetch_sub(event.size, Ordering::Relaxed);
                            if let Err(e) = result
                                && let Some(h) = host.upgrade()
                            {
                                let mut h = h.lock().unwrap();
                                if event.target.room(&h.rooms).is_ok() {
                                    let room = &mut h.rooms[event.target.slot];
                                    let reason = format!(
                                        "History may have gaps · Git publication failed · {e}"
                                    );
                                    room.recording_error = Some(reason.clone());
                                    room.error(&reason);
                                    h.wake(Change::All);
                                }
                            }
                        }
                    }
                }
            })?;
        Ok(worker)
    }

    pub(in crate::host) fn attach(&self, slot: usize, provider: &str) -> Recorder {
        self.attach_at(slot, provider, None)
    }

    pub(super) fn attach_at(
        &self,
        slot: usize,
        provider: &str,
        checkout: Option<String>,
    ) -> Recorder {
        let writer = self.clone();
        let provider = provider.to_owned();
        Box::new(move |room, item| {
            if let Observation::Item { turn, id, .. } = &item
                && (turn.len() > 256 || id.len() > 256 || id.is_empty())
            {
                return Err("History omission · missing or oversized item identity".into());
            }
            let size = match &item {
                Observation::Submit { text, packet } => text.len() + packet.len(),
                Observation::Delivery { source, .. } => source.len(),
                Observation::Item { body, .. } => body.len(),
            };
            let busy = "Conversation recording full or unavailable · pause and reopen";
            if room.thread.is_empty()
                || room.thread.len() > 128
                || room.turn.len() > 256
                || writer
                    .bytes
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                        n.checked_add(size).filter(|&b| b <= 8 << 20)
                    })
                    .is_err()
            {
                return Err(busy.into());
            }
            let mut target = Target::new(room, slot, &provider, &writer.scope);
            if let Some(expected) = &checkout {
                if expected != &room.cwd {
                    writer.bytes.fetch_sub(size, Ordering::Relaxed);
                    return Err("Provider changed the assignment directory".into());
                }
                target.bind = true;
            }
            let event = Event {
                target,
                turn: room.turn.clone(),
                at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                size,
                item,
                posted: String::new(),
                index_lock: std::path::PathBuf::new(),
            };
            if writer.tx.try_send(Work::Put(event)).is_err() {
                writer.bytes.fetch_sub(size, Ordering::Relaxed);
                return Err(busy.into());
            }
            Ok(())
        })
    }

    pub(in crate::host) fn flush(&self, finish: bool) -> io::Result<()> {
        let (done, rx) = mpsc::sync_channel(1);
        self.tx
            .send(Work::Flush(finish, done))
            .map_err(|_| io::Error::other("Recorder stopped"))?;
        rx.recv_timeout(Duration::from_secs(60))
            .map_err(io::Error::other)
    }
}

impl Event {
    fn finish(&self, shared: &Shared, stored: io::Result<String>) {
        if stored.is_ok() && !matches!(self.item, Observation::Submit { .. }) {
            return;
        }
        let mut host = shared.lock().unwrap();
        let slot = self.target.slot;
        let Host {
            rooms,
            provider,
            stopping,
            offline,
            writer,
            ..
        } = &mut *host;
        let Ok(room) = self.target.room(rooms) else {
            return;
        };
        let error = stored
            .as_ref()
            .err()
            .map(|e| format!("Conversation capture failed · {e}"));
        if let Observation::Submit { text, packet } = &self.item {
            let sent = if stopping.is_some()
                || offline.is_some()
                || !room.pending
                || room.turn != self.turn
                || self.target.owner
                    != Target::new(room, slot, provider.key(), &writer.as_ref().unwrap().scope)
                        .owner
            {
                Err("Conversation changed before delivery".into())
            } else if let Some(e) = error.as_ref().or(room.recording_error.as_ref()) {
                Err(e.clone())
            } else {
                provider.recorded(room, slot, packet.clone(), stored.expect("checked"))
            };
            if let Err(reason) = sent {
                let room = &mut rooms[slot];
                room.pending = false;
                room.unsent = Some(text.clone());
                if error.is_some() {
                    room.recording_error = error;
                }
                room.error(&format!(
                    "{reason} · not sent · recover with /touchstone draft"
                ));
                host.advance(slot);
                host.wake(Change::All);
            }
        } else if let Some(reason) = error {
            let room = &mut rooms[slot];
            room.recording_error = Some(reason.clone());
            room.error(&reason);
            host.wake(Change::All);
        }
    }

    fn source(&self) -> String {
        format!("sent-{}", self.posted.replace(['/', '.'], "-"))
    }

    fn prepare(
        &mut self,
        opened: &mut Vec<(Target, Arc<History>, (u64, u64))>,
        gate: &Mutex<Vec<Archive>>,
        dir: &Path,
        host: &Weak<Mutex<Host>>,
    ) -> io::Result<()> {
        let root = self.target.directory(dir);
        let repo = if let Some((_, repo, id)) =
            opened.iter().find(|(t, _, _)| t.owner == self.target.owner)
        {
            if directory_id(&root)? != *id {
                return Err(io::Error::other(STALE));
            }
            repo.clone()
        } else {
            let mut active = gate.lock().unwrap();
            let (repo, _) = self.target.repository(&mut active, dir, true)?;
            let archive = active
                .iter_mut()
                .find(|a| Arc::ptr_eq(&a.repo, &repo))
                .expect("opened checkout");
            archive.begin(host)?;
            opened.retain(|(t, _, _)| t.slot != self.target.slot);
            opened.push((self.target.clone(), repo.clone(), archive.git));
            repo
        };
        self.index_lock = repo.git_dir().join("index.lock");
        if let Observation::Submit { text, .. } = &self.item {
            self.posted = repo.post(&stamp(self.at)?, text)?;
        }
        Ok(())
    }

    fn publish(&self, repo: &History) -> io::Result<String> {
        let tip = repo.tip(repo.branch())?;
        let now = self.at;
        match &self.item {
            Observation::Submit { text, packet } => {
                let facts = format!(
                    "Role: user\nObserved: {now}\nDelivery: unknown\nObservation: {}\nRequest: {packet}\n",
                    self.source()
                );
                let pin = repo.commit_post(&tip, &self.posted, text, &facts)?;
                repo.saves()?;
                Ok(pin.revision)
            }
            Observation::Delivery {
                source,
                turn,
                accepted,
            } => {
                let status = if *accepted {
                    "acknowledged"
                } else {
                    "rejected"
                };
                let key = key(turn, "", status)?;
                let event = format!(
                    "Observation: {key}\nSubmitted: {source}\nTurn: {turn:?}\nDelivery: {status}\nObserved: {now}"
                );
                repo.event(repo.branch(), &tip, &event)
            }
            Observation::Item {
                turn,
                id,
                kind,
                phase,
                body,
                at,
            } => {
                let at = if *at == 0 { now } else { *at };
                let echo = key(turn, "", "acknowledged")?;
                let key = key(turn, id, phase)?;
                let details = format!(
                    "Observation: {key}\nTurn: {turn:?}\nItem: {id:?}\nStatus: {phase}\nObserved: {at}\n"
                );
                if *kind == "item" {
                    if let Some((_, prior)) = repo.find_event(&key)?
                        && field(&prior, "Native: ")? == body.replace(['\r', '\n'], " ")
                    {
                        return Ok(tip);
                    }
                    use crate::json::Json;
                    let action = harness_wire::object(body)
                        .ok()
                        .and_then(|v| {
                            ["description", "command", "tool", "name", "type"]
                                .into_iter()
                                .map(|k| v.text(k))
                                .find(|s| !s.trim().is_empty())
                        })
                        .unwrap_or_else(|| "tool event".into());
                    let label = wire::label(&action);
                    return repo.event(
                        repo.branch(),
                        &tip,
                        &format!(
                            "Action: {phase} · {label}\n{details}Native: {}",
                            body.replace(['\r', '\n'], " ")
                        ),
                    );
                }
                if let Some(pin) = lookup(repo, &key)? {
                    if repo.read(&pin.source())? != *body {
                        return Err(io::Error::other(
                            "Native message identity returned different text",
                        ));
                    }
                    return Ok(tip);
                }
                let role = if *kind == "you" { "user" } else { "assistant" };
                if *kind == "you"
                    && let Some(pin) = unbound(repo, &echo, body)?
                {
                    return repo.event(
                        repo.branch(),
                        &tip,
                        &format!(
                            "{details}Original: {}:{}\nObservation: bound-{}",
                            pin.revision, pin.path, pin.revision
                        ),
                    );
                }
                let facts = format!("Role: {role}\n{details}");
                Ok(repo
                    .observed(repo.branch(), &tip, &stamp(at)?, body, &facts)?
                    .revision)
            }
        }
    }
}

pub(super) fn key(turn: &str, id: &str, phase: &str) -> io::Result<String> {
    if turn.len() > 256
        || id.len() > 256
        || (id.is_empty() && !matches!(phase, "acknowledged" | "rejected"))
    {
        return Err(io::Error::other("Missing or oversized item identity"));
    }
    let mut key = phase.to_owned();
    for part in [turn, id] {
        key.push('-');
        for b in part.bytes() {
            write!(key, "{b:02x}").unwrap();
        }
    }
    Ok(key)
}

fn field<'a>(event: &'a str, name: &str) -> io::Result<&'a str> {
    event
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .ok_or_else(|| io::Error::other("Missing event reference"))
}

fn reference(value: &str) -> io::Result<Pin> {
    let (revision, path) = value
        .split_once(':')
        .ok_or_else(|| io::Error::other("Bad reference"))?;
    Ok(Pin {
        revision: revision.into(),
        path: path.into(),
    })
}

// The echo may arrive after the send acknowledgement. Bind it once, by native
// turn and exact bytes. Identical prompts in distinct turns remain independent.
fn unbound(repo: &History, echo: &str, body: &str) -> io::Result<Option<Pin>> {
    let Some((_, event)) = repo.find_event(echo)? else {
        return Ok(None);
    };
    let source = field(&event, "Submitted: ")?;
    let pin = if source.starts_with("sent-") {
        lookup(repo, source)?.ok_or_else(|| io::Error::other("Missing submission"))?
    } else {
        reference(source)?
    };
    if repo
        .find_event(&format!("bound-{}", pin.revision))?
        .is_some()
        || repo.read(&pin.source())? != body
    {
        return Ok(None);
    }
    Ok(Some(pin))
}

pub(super) fn lookup(repo: &History, key: &str) -> io::Result<Option<Pin>> {
    let Some((revision, event)) = repo.find_event(key)? else {
        return Ok(None);
    };
    if let Ok(path) = field(&event, "Body: ") {
        return Ok(Some(Pin {
            revision,
            path: path.into(),
        }));
    }
    reference(field(&event, "Original: ")?).map(Some)
}

impl Archive {
    // One byte per active recorder, no queued data. Only an orderly drain
    // can clear it. A resume page may omit the tail lost on process death.
    fn begin(&mut self, host: &Weak<Mutex<Host>>) -> io::Result<()> {
        if self.recording.is_some() {
            return Ok(());
        }
        let path = self.repo.git_dir().join("touchstone-recording");
        if path.try_exists()? && !path.symlink_metadata()?.is_file() {
            return Err(io::Error::other("Invalid recorder marker"));
        }
        let mut file = File::options()
            .write(true)
            .read(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        file.try_lock()
            .map_err(|_| io::Error::other("Recorder already active"))?;
        if file.metadata()?.len() != 0 {
            let note = "History may have gaps · previous recorder did not drain";
            self.repo.event(
                self.repo.branch(),
                &self.repo.tip(self.repo.branch())?,
                &format!("Recording: interrupted\n{note}"),
            )?;
            if let Some(shared) = host.upgrade() {
                let mut h = shared.lock().unwrap();
                if self.target.room(&h.rooms).is_ok() {
                    h.rooms[self.target.slot].note("system", note);
                    h.wake(Change::All);
                }
            }
        }
        file.write_all(b"1")?;
        file.sync_all()?;
        self.recording = Some(file);
        Ok(())
    }

    fn edits(&self, dir: &Path, host: &Weak<Mutex<Host>>) -> bool {
        let result = directory_id(&self.target.directory(dir)).and_then(|id| {
            if id != self.git {
                return Err(io::Error::other(STALE));
            }
            self.repo.saves()
        });
        if let Err(e) = &result {
            self.target.save_error(host, e);
        }
        result.is_ok()
    }
}

impl Target {
    fn save_error(&self, host: &Weak<Mutex<Host>>, e: &io::Error) {
        if let Some(host) = host.upgrade() {
            let mut h = host.lock().unwrap();
            if self.room(&h.rooms).is_ok() {
                let room = &mut h.rooms[self.slot];
                room.error(&format!("Cannot capture editor save · {e}"));
                h.wake(Change::All);
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod watch;

#[test]
fn saturated_queue_rejects_visibly_without_losing_accepted_work() {
    let (tx, rx) = mpsc::sync_channel(1);
    let writer = Writer {
        tx,
        bytes: Arc::new(AtomicUsize::new(0)),
        scope: Scope::new(None),
    };
    let mut room = Room::default();
    room.thread = "test".into();
    room.recorder = Some(writer.attach(0, "codex"));
    for body in ["first", "second"] {
        room.observe(Observation::Item {
            turn: "t".into(),
            id: body.into(),
            kind: "agent",
            phase: "complete",
            body: body.into(),
            at: 1,
        });
    }
    assert!(
        room.recording_error
            .as_deref()
            .is_some_and(|s| s.contains("recording full"))
    );
    assert_eq!(writer.bytes.load(Ordering::Relaxed), 5);
    assert!(
        matches!(rx.try_recv(),Ok(Work::Put(Event{item:Observation::Item{body,..},..})) if body=="first")
    );
}
