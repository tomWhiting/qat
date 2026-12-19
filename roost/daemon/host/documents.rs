//! A client can stop waiting at any point. Only this host talks to the worker.
//! The assignment and its outcome live on the worker branch, even after restart.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::mpsc;
use touchstone::{Assignment, Source};
use touchstone_history::{History, Pin, stamp};

pub(super) mod capture;
mod review;
use review::{Job, review};

const MAIN: &str = "main";

const CONTRACT: &str = "Return the requested text. The host records source references.";
const STALE: &str = "Conversation or selection changed · select again";

// Launch compatibility includes mutable settings and credentials. Archive ownership
// only uses the named account and its storage namespace.
#[derive(Clone)]
pub(super) struct Scope {
    name: Arc<str>,
    home: Option<Arc<Path>>,
    legacy: Option<u64>,
    gate: Arc<Mutex<Vec<Archive>>>,
}

impl Scope {
    pub(super) fn new(launch: Option<&Launch>) -> Self {
        let get = |key: &str| match launch {
            Some(l) => l
                .cmd
                .get_envs()
                .find_map(|(k, v)| (k == key).then_some(v).flatten().map(ToOwned::to_owned)),
            None => std::env::var_os(key),
        };
        let home = get("CODEX_HOME")
            .or_else(|| get("HOME").map(|p| Path::new(&p).join(".codex").into_os_string()));
        let names = ["ROOST_IDENTITY", "LYX_IDENTITY", "LYX_AGENT"].map(get);
        Self {
            home: touchstone_history::home(get).ok().map(Into::into),
            name: format!("{home:?} {names:?}").into(),
            legacy: launch.map(|l| l.identity),
            gate: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

#[derive(Clone)]
struct Roots {
    sessions: PathBuf,
    legacy: PathBuf,
}

impl Scope {
    fn roots(&self, socket: &Path) -> io::Result<Roots> {
        let home = self
            .home
            .as_deref()
            .ok_or_else(|| io::Error::other("Expected an absolute TOUCHSTONE_HOME or HOME"))?;
        Ok(Roots {
            sessions: touchstone_history::sessions(home)?,
            legacy: socket
                .parent()
                .ok_or_else(|| io::Error::other("Missing project"))?
                .canonicalize()?,
        })
    }
}

#[derive(Clone)]
struct Target {
    slot: usize,
    thread: Box<str>,
    owner: String,
    old: Box<str>,
    cwd: Box<str>,
    bind: bool,
    native: bool,
}

// Cache the verified checkout, never its moving tip or its message bodies.
struct Archive {
    target: Target,
    repo: Arc<History>,
    git: (u64, u64),
    recording: Option<File>,
}

fn directory_id(path: &Path) -> io::Result<(u64, u64)> {
    let meta = path.join(".git").symlink_metadata()?;
    if !(meta.is_dir() || meta.is_file()) || !path.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("Expected a private history directory"));
    }
    Ok((meta.dev(), meta.ino()))
}

impl Target {
    fn new(r: &Room, slot: usize, provider: &str, scope: &Scope) -> Self {
        let identity = scope.legacy;
        let old = format!(
            "Provider: {provider}\nIdentity: {identity:?}\nThread: {}\nProject: {}",
            r.thread, r.cwd
        );
        Self {
            slot,
            thread: r.thread.as_str().into(),
            owner: format!(
                "Provider: {provider}\nAccount: {}\nThread: {:?}\nProject: {:?}",
                scope.name, r.thread, r.cwd
            ),
            old: old.into(),
            cwd: r.cwd.as_str().into(),
            bind: false,
            native: provider == "touchstone",
        }
    }
    fn room<'a>(&self, rooms: &'a [Room]) -> io::Result<&'a Room> {
        rooms
            .get(self.slot)
            .filter(|r| r.thread == self.thread.as_ref())
            .ok_or_else(|| io::Error::other(STALE))
    }

    fn key(&self) -> String {
        // A locator, never authority. Compare the complete owner on open.
        let key = self.owner.bytes().fold(0xcbf29ce484222325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        format!("{key:016x}")
    }

    fn directory(&self, dir: &Roots) -> io::Result<PathBuf> {
        let cwd = Path::new(self.cwd.as_ref());
        if (cwd.parent() == Some(dir.legacy.as_path())
            || cwd.ancestors().nth(2) == Some(dir.sessions.as_path()))
            && cwd
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("job-"))
        {
            return Ok(cwd.to_owned());
        }
        // Linked worktrees keep reciprocal, absolute Git paths. Never relocate
        // an existing checkout or silently split its history at an upgrade.
        let key = self.key();
        let legacy = dir.legacy.join(format!("touchstone-{key}"));
        let mut hash = DefaultHasher::new();
        self.old.hash(&mut hash);
        let earlier = dir
            .legacy
            .join(format!("touchstone-{:016x}", hash.finish()));
        if legacy.try_exists()? || earlier.try_exists()? {
            if dir.sessions.join(&key).join("prime").try_exists()? {
                return Err(io::Error::other("Ambiguous conversation history"));
            }
            return Ok(legacy);
        }
        touchstone_history::session(&dir.sessions, &key)
    }

    fn rescue(&self, dir: &Roots) -> PathBuf {
        dir.sessions.join(format!(".{}.unsent", self.key()))
    }

    fn repository(
        &self,
        active: &mut Vec<Archive>,
        dir: &Roots,
        create: bool,
    ) -> io::Result<(Arc<History>, std::path::PathBuf)> {
        if self.native {
            let project = dir
                .legacy
                .parent()
                .ok_or_else(|| io::Error::other("Missing project"))?;
            let repo = touchstone_history::resume(&dir.sessions, &self.thread, project)?;
            let path = repo.root().to_owned();
            return Ok((Arc::new(repo), path));
        }
        let path = self.directory(dir)?;
        if let Some(cached) = active
            .iter()
            .find(|a| a.target.owner == self.owner && a.target.slot == self.slot)
        {
            if directory_id(&path)? != cached.git {
                return Err(io::Error::other("History directory changed · reopen first"));
            }
            if cached.repo.git_dir().join("index.lock").try_exists()? {
                if cached.repo.branch() == MAIN {
                    History::open(&path)?;
                } else {
                    History::linked(&path)?;
                }
            }
            return Ok((cached.repo.clone(), path));
        }
        let repo = if path == Path::new(self.cwd.as_ref()) {
            directory_id(&path)?;
            let repo = History::linked(&path)?;
            let binding = format!("Observation: worker-owner\n{}", self.owner);
            match repo.find_event("worker-owner")? {
                Some((id, _)) if repo.metadata(&id)? == binding => (),
                None if self.bind && create => {
                    repo.event(repo.branch(), &repo.tip(repo.branch())?, &binding)?;
                }
                _ => return Err(io::Error::other("Assignment belongs to another thread")),
            }
            repo
        } else {
            if self.bind {
                return Err(io::Error::other("Unexpected assignment directory"));
            }
            self.primary(&path, &dir.legacy, create)?
        };
        let repo = Arc::new(repo);
        active.retain(|a| a.target.slot != self.slot);
        active.push(Archive {
            target: self.clone(),
            repo: repo.clone(),
            git: directory_id(&path)?,
            recording: None,
        });
        Ok((repo, path))
    }

    fn primary(&self, path: &Path, dir: &Path, create: bool) -> io::Result<History> {
        if !path.try_exists()? {
            let mut key = DefaultHasher::new();
            self.old.hash(&mut key);
            let old = dir.join(format!("touchstone-{:016x}", key.finish()));
            if old.try_exists()? && old.symlink_metadata()?.is_dir() {
                let h = History::open(&old)?;
                let tip = h.tip("owner")?;
                let owner = h.metadata(&tip)?;
                if owner == self.old.as_ref() {
                    h.event("owner", &tip, &self.owner)?;
                } else if owner != self.owner {
                    return Err(io::Error::other("Different history owner"));
                }
                fs::rename(old, path)?;
            }
        }
        let repo = if path.try_exists()? {
            if !path.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("Expected a private history directory"));
            }
            History::open(path)?
        } else if create {
            // Publish a complete repository, never a partially initialised owner.
            let stage = path
                .parent()
                .unwrap()
                .join(format!(".starting-{}", unique()?));
            let h = History::create(&stage)?;
            h.fork("owner", &h.tip(MAIN)?)?;
            h.event("owner", &h.tip("owner")?, &self.owner)?;
            fs::rename(&stage, path)?;
            History::open(path)?
        } else {
            return Err(io::Error::other(
                "No Touchstones here · select a reply and choose Keep as Touchstone",
            ));
        };
        if repo.metadata(&repo.tip("owner")?)? != self.owner {
            return Err(io::Error::other(
                "Touchstone history belongs to another conversation",
            ));
        }
        Ok(repo)
    }

    fn cancel(&self, shared: &Shared, id: &str) -> io::Result<()> {
        let mut host = shared.lock().unwrap();
        let Host {
            rooms,
            provider,
            scoped,
            ..
        } = &mut *host;
        if !scoped.iter().any(|(s, key)| *s == self.slot && key == id) {
            return Err(io::Error::other("No active assignment with that ID here"));
        }
        provider
            .cancel_scoped(self.room(rooms)?, id)
            .map_err(io::Error::other)
    }
}

pub(super) fn request(
    shared: &Shared,
    socket: &Path,
    n: usize,
    arg: &str,
) -> Result<String, String> {
    handle(shared, socket, n, arg).map_err(|e| e.to_string())
}

fn handle(shared: &Shared, socket: &Path, n: usize, arg: &str) -> io::Result<String> {
    if arg.contains('\0') {
        return Err(io::Error::other("Invalid Touchstone request"));
    }
    let slot = n
        .checked_sub(1)
        .ok_or_else(|| io::Error::other("Expected slot"))?;
    let (guard, arg) = arg
        .split_once('\t')
        .map_or((None, arg), |(g, a)| (Some(g), a));
    let (op, args) = arg.split_once(' ').unwrap_or((arg, ""));
    let (target, selected, writer, scope) = {
        let h = shared.lock().unwrap();
        let r = h
            .rooms
            .get(slot)
            .ok_or_else(|| io::Error::other("No such slot"))?;
        if r.thread.is_empty() || h.stopping.is_some() {
            return Err(io::Error::other("Open a saved conversation first"));
        }
        if r.observer.is_some() && !matches!(op, "" | "list" | "open" | "preview") {
            return Err(io::Error::other("Read-only conversation"));
        }
        if guard.is_some_and(|g| g != r.thread) {
            return Err(io::Error::other(STALE));
        }
        if op == "agent"
            && (!h
                .provider
                .capabilities()
                .split_whitespace()
                .any(|v| v == "worktree-agent")
                || h.writer.is_none())
        {
            return Err(io::Error::other(
                "An interactive assignment needs a recording Codex host",
            ));
        }
        if op == "work"
            && !h
                .provider
                .capabilities()
                .split_whitespace()
                .any(|c| c == "scoped")
        {
            return Err(io::Error::other(
                "Provider cannot isolate selected text · nothing sent",
            ));
        }
        if op == "draft"
            && let Some(text) = &r.unsent
        {
            return Ok(format!("Unsent draft\n{text}"));
        }
        let target = Target::new(r, slot, h.provider.key(), &h.history);
        let selected = if op == "keep" && !args.contains('/') {
            selections(r, args)?
        } else {
            vec![]
        };
        (target, selected, h.writer.clone(), h.history.clone())
    };
    if op == "cancel" {
        target.cancel(shared, args)?;
        return Ok(format!("Requested cancellation · {args}"));
    }
    let dir = scope.roots(socket)?;
    let gate = scope.gate;

    if op == "draft" && target.native {
        return Err(io::Error::other("No unsent recording draft"));
    }
    if op == "draft" {
        let mut path = target.rescue(&dir);
        if !path.try_exists()? {
            let root = target.directory(&dir)?;
            path = dir.legacy.join(format!(
                ".{}.unsent",
                root.file_name().unwrap().to_string_lossy()
            ));
            if !path.try_exists()? {
                path = root.join(".git/unsent");
            }
        }
        let meta = path
            .symlink_metadata()
            .map_err(|_| io::Error::other("No unsent recording draft"))?;
        if !meta.is_file() {
            return Err(io::Error::other("Invalid draft"));
        }
        return Ok(format!(
            "Earlier unsent draft\n{}",
            fs::read_to_string(path)?
        ));
    }
    let needs_original = matches!(op, "messages" | "keep") || args.contains("--from HEAD ");
    if needs_original && let Some(writer) = writer.as_ref() {
        writer.flush(false)?;
    }
    let mut guard = gate.lock().unwrap();
    let (repo, root) = target.repository(&mut guard, &dir, !selected.is_empty())?;
    if op == "path" {
        return Ok(root.display().to_string());
    }
    if matches!(op, "append" | "messages")
        || (matches!(op, "work" | "agent" | "open")
            && args
                .split_whitespace()
                .next()
                .is_some_and(|id| id.contains("@current")))
    {
        repo.saves()?;
    }
    if op == "messages" {
        let offset = if args.is_empty() {
            0
        } else {
            args.parse().map_err(io::Error::other)?
        };
        return Ok(format!("{}\n{}", root.display(), repo.messages(offset)?));
    }
    let mut inputs = Vec::new();
    let mut observed = String::new();
    let mut origin = None;
    let instruction = match op {
        "keep" => {
            if selected.is_empty() {
                inputs = review::resolve(&repo, args)?;
            }
            for Selection {
                body, range, key, ..
            } in selected
            {
                let pin = match capture::lookup(&repo, &key)? {
                    Some(pin) => pin,
                    None if writer.is_none() && !target.native => repo.observed(
                        repo.branch(),
                        &repo.tip(repo.branch())?,
                        &stamp(0)?,
                        &body,
                        &format!("Observation: {key}\n"),
                    )?,
                    None => return Err(io::Error::other("No complete recording of this message")),
                };
                if repo.read(&pin.source())? != body {
                    return Err(io::Error::other(STALE));
                }
                inputs.push((pin, range));
            }
            None
        }
        "work" | "agent" => {
            let (id, task) = args
                .split_once(' ')
                .filter(|(_, t)| !t.trim().is_empty())
                .ok_or_else(|| io::Error::other("Use work ID TASK"))?;
            inputs = review::resolve(&repo, id)?;
            writeln!(observed, "From: {id}").unwrap();
            if let Some(rest) = task.strip_prefix("--from ") {
                let (start, task) = rest
                    .split_once(' ')
                    .filter(|(_, t)| !t.trim().is_empty())
                    .ok_or_else(|| io::Error::other("Expected --from REV TASK"))?;
                origin = Some(if start == "HEAD" {
                    repo.tip(repo.branch())?
                } else {
                    start.to_owned()
                });
                Some(task)
            } else {
                Some(task)
            }
        }
        _ => return review(&repo, &root, op, args, shared, slot, target.native),
    };
    if target.native && op == "keep" {
        let sources = inputs.iter().map(review::source).collect::<Vec<_>>();
        return Ok(format!("Kept {}", repo.keep(&sources)?));
    }
    let id = unique()?;
    let origin = origin.as_deref().unwrap_or(&inputs[0].0.revision);
    let mut job = Job::start(&repo, &id, &inputs, origin)?;
    let Some(instruction) = instruction else {
        job.save(&repo, "pinned")?;
        return Ok(format!("Kept {id}\n{}", job.details));
    };
    let skill = repo.observed(
        &job.branch,
        &job.tip,
        &stamp(0)?,
        instruction,
        "Role: task\n",
    )?;
    writeln!(job.details, "Action: {op} · {}", wire::label(instruction)).unwrap();
    let sources = inputs.iter().map(review::source).collect::<Vec<_>>();
    let contract = if op == "agent" {
        "Work in this conversation checkout. Use Git to inspect other revisions as needed. Report your result in this session."
    } else {
        CONTRACT
    };
    let assignment = Assignment {
        id: &id,
        inputs: &sources,
        instructions: &[skill.source()],
        return_contract: contract,
    };
    let prompt =
        touchstone_execution::prompt(&assignment, |s| repo.read(s).map_err(|e| e.to_string()))
            .map_err(io::Error::other)?;
    writeln!(
        observed,
        "Skill: {}:{}\nContract: {contract}",
        skill.revision, skill.path
    )
    .unwrap();
    // Unknown is durable BEFORE submission. Reading it never resends a request.
    job.tip = skill.revision;
    job.details.push_str(&observed);
    job.save(
        &repo,
        if op == "agent" {
            "interactive"
        } else {
            "unknown"
        },
    )?;
    if let Err(e) = repo.worktree(&job.branch) {
        job.save(&repo, "failed")?;
        return Err(e);
    }
    if op == "agent" {
        let cwd = fs::canonicalize(root.parent().unwrap().join(&job.branch))?
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("Invalid worktree path"))?;
        drop(guard);
        let result = launch_agent(shared, &target, &cwd, &prompt);
        if result.is_err() {
            job.save(&repo, "failed")?;
        }
        return result.map(|slot| format!("Agent {id} · slot {slot}\n{cwd}"));
    }
    drop(guard);
    let (tx, rx) = mpsc::sync_channel(1);
    let launch = {
        let mut host = shared.lock().unwrap();
        let Host {
            rooms,
            provider,
            scoped,
            stopping,
            offline,
            ..
        } = &mut *host;
        let room = target.room(rooms)?;
        if stopping.is_some() || offline.is_some() {
            Err("Host offline".into())
        } else {
            provider
                .scoped(room, &id, &prompt, tx)
                .map(|()| scoped.push((slot, id.clone())))
        }
    };
    if let Err(e) = launch {
        job.save(&repo, "failed")?;
        return Err(io::Error::other(e));
    }
    let result = rx
        .recv_timeout(Duration::from_secs(120))
        .map(|(outcome, evidence)| {
            writeln!(job.details, "Provider: {evidence:?}").unwrap();
            outcome
        });
    if result.is_err() {
        let _ = target.cancel(shared, &id);
    }
    // Keep stop guarded until the outcome has been recorded.
    let mut guard = gate.lock().unwrap();
    let outcome = (|| {
        let (repo, _) = target.repository(&mut guard, &dir, false)?;
        match result {
            Ok(Ok(text)) if !text.trim().is_empty() && !text.contains('\0') => {
                job.propose(&repo, &text)?;
                review(&repo, &root, "preview", &id, shared, slot, target.native)
            }
            Err(_) => Err(io::Error::other(format!(
                "Delivery unknown · {id} · no automatic retry"
            ))),
            other => {
                let e = other
                    .expect("received")
                    .err()
                    .unwrap_or_else(|| "Invalid Markdown result".into());
                job.save(
                    &repo,
                    if e == "cancelled" {
                        "cancelled"
                    } else {
                        "failed"
                    },
                )?;
                Err(io::Error::other(format!("{id} · {e}")))
            }
        }
    })();
    shared.lock().unwrap().scoped.retain(|(_, key)| key != &id);
    outcome
}

fn launch_agent(shared: &Shared, target: &Target, cwd: &str, prompt: &str) -> io::Result<String> {
    let mut h = shared.lock().unwrap();
    target.room(&h.rooms)?;
    let slot = h.rooms.len();
    let recorder = h
        .writer
        .as_ref()
        .ok_or_else(|| io::Error::other("Recorder unavailable"))?
        .attach_at(slot, h.provider.key(), Some(cwd.into()));
    h.command("new", 0, "").map_err(io::Error::other)?;
    h.rooms[slot].cwd = cwd.into();
    h.rooms[slot].recorder = Some(recorder);
    match h.command("send", slot + 1, prompt) {
        Ok(n) => Ok(n),
        Err(e) => {
            h.rooms.pop();
            Err(io::Error::other(e))
        }
    }
}

fn unique() -> io::Result<String> {
    // A clock alone can repeat, including across slots on the same host.
    static SEQUENCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    Ok(format!(
        "{:016x}{:08x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos(),
        SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

fn range(text: &str) -> io::Result<Range<usize>> {
    let invalid = || io::Error::other("Expected a nonempty byte range START..END");
    let (a, b) = text.split_once("..").ok_or_else(invalid)?;
    let a = a.parse().map_err(|_| invalid())?;
    let b = b.parse().map_err(|_| invalid())?;
    (a < b).then_some(a..b).ok_or_else(invalid)
}

struct Selection {
    body: String,
    range: Option<Range<usize>>,
    key: String,
}

fn selections(r: &Room, arg: &str) -> io::Result<Vec<Selection>> {
    let stale = || io::Error::other(STALE);
    let arg = if let Some((rev, ids)) = arg.split_once('@') {
        if rev.parse::<u64>().ok() != Some(r.rev) {
            return Err(stale());
        }
        ids
    } else {
        arg
    };
    let mut out = vec![];

    let mut last = 0;
    for part in arg.split(',') {
        let msg;
        let mut span = None;
        if arg.is_empty() {
            msg = r
                .entries
                .iter()
                .rev()
                .find(|e| e.kind == "agent")
                .ok_or_else(stale)?;
        } else {
            let (id, bytes) = part.split_once(':').unwrap_or((part, ""));
            let id = id.parse::<u64>().map_err(|_| stale())?;
            msg = r.entries.iter().find(|e| e.id == id).ok_or_else(stale)?;
            if !bytes.is_empty() {
                span = Some(range(bytes)?);
            }
        }

        if msg.id <= last
            || msg.clipped
            || msg
                .body
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            || !matches!(msg.kind, "agent" | "you")
            || (!r.turn.is_empty() && msg.turn == r.turn)
            || span
                .as_ref()
                .is_some_and(|s| msg.body.get(s.clone()).is_none())
        {
            return Err(io::Error::other("Select complete text messages in order"));
        }
        last = msg.id;
        out.push(Selection {
            body: msg.body.clone(),
            range: span,
            key: capture::key(&msg.turn, &msg.key, "complete")?,
        });
    }
    Ok(out)
}
