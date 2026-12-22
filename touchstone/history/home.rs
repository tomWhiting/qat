//! A client supplies the session owner's environment, never its socket path.
#![expect(
    clippy::disallowed_types,
    reason = "A fixed number of home, session and checkout paths per owner"
)]
use super::{EVENT, History, git, invalid};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

/// Resolve the settings and history home without touching disk.
/// # Errors
/// A missing or relative home cannot identify a stable store.
pub fn home(mut get: impl FnMut(&str) -> Option<OsString>) -> io::Result<PathBuf> {
    get("TOUCHSTONE_HOME")
        .map(PathBuf::from)
        .or_else(|| get("HOME").map(|p| PathBuf::from(p).join(".touchstone")))
        .filter(|p| p.is_absolute())
        .ok_or_else(|| invalid("expected an absolute TOUCHSTONE_HOME or HOME"))
}

fn directory(path: &Path, private: bool) -> io::Result<PathBuf> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    if !path.try_exists()? {
        match dir.create(path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() {
        return Err(invalid("expected a Touchstone directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & (if private { 0o077 } else { 0o022 }) != 0 {
            return Err(invalid("unsafe Touchstone directory permissions"));
        }
    }
    path.canonicalize()
}

/// # Errors
/// Refuse symlinks and non-private session storage.
pub fn sessions(home: &Path) -> io::Result<PathBuf> {
    directory(&directory(home, false)?.join("sessions"), true)
}

/// # Errors
/// Only opaque session IDs can select a history. Reject redirected parents.
pub fn session(root: &Path, id: &str) -> io::Result<PathBuf> {
    if id.len() != 16 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid("invalid Touchstone session ID"));
    }
    Ok(directory(&root.join(id), true)?.join("prime"))
}

/// # Errors
/// A new conversation never attaches to an existing checkout.
#[expect(clippy::disallowed_macros, reason = "One 16 digit random session name")]
pub fn begin() -> io::Result<History> {
    let root = sessions(&home(|k| std::env::var_os(k))?)?;
    let id = format!("{:016x}", git::nonce());
    let h = History::create(&session(&root, &id)?)?;
    h.fork("owner", &h.tip("main")?)?;
    h.event(
        "owner",
        &h.tip("owner")?,
        &owner(&id, &std::env::current_dir()?),
    )?;
    Ok(h)
}

impl History {
    /// Publish an independent conversation with identical ancestors through
    /// one original message. No worker or provider starts.
    /// # Errors
    /// Reject non-message origins, foreign histories and incomplete copies.
    #[expect(
        clippy::disallowed_macros,
        reason = "Private session ID and bounded provenance fields"
    )]
    pub fn branch_session(&self, passage: &super::Source<'_>, binding: &str) -> io::Result<String> {
        let revision = passage.revision;
        git::revision(revision)?;
        git::revision(binding)?;
        self.git(&["merge-base", "--is-ancestor", binding, &self.tip("main")?])?;
        self.git(&["merge-base", "--is-ancestor", revision, binding])?;
        if !self.context(|pins, _| Ok(pins.iter().any(|p| p.revision == revision)))? {
            return Err(invalid("select an original conversation message"));
        }
        self.copy_prefix(
            revision,
            &format!("Parent-Binding: {binding}"),
            Some(passage),
        )
    }

    /// Fork through an answer, immediately before a prompt, or at the current tip.
    /// Run IDs are opaque. Never interpret client input as a Git revision.
    /// # Errors
    /// Reject missing turns, non-message records, busy tips and foreign projects.
    #[expect(
        clippy::disallowed_macros,
        reason = "checked object IDs and short branch provenance"
    )]
    pub fn branch_turn(&self, turn: &str, before: bool) -> io::Result<String> {
        if turn.is_empty() && !before {
            let _lock = self.turn_lock()?;
            return self.copy_prefix(&self.tip("main")?, "At: tip", None);
        }
        if turn.is_empty() || turn.len() > 256 || turn.contains(char::is_control) {
            return Err(invalid("invalid turn ID"));
        }
        let (item, role) = if before {
            ("prompt-user", "user")
        } else {
            ("answer", "assistant")
        };
        let key = item_key(turn, item, "complete")?;
        let (id, event) = self
            .find_event(&key)?
            .ok_or_else(|| invalid("no recorded turn here"))?;
        let field = |prefix: &str| event.lines().find_map(|line| line.strip_prefix(prefix));
        if field("Role: ") != Some(role)
            || field("Observation: ") != Some(&key)
            || !self.context(|pins, _| Ok(pins.iter().any(|p| p.revision == id)))?
        {
            return Err(invalid("select an original conversation turn"));
        }
        if !before {
            return self.copy_prefix(&id, "At: answer", None);
        }
        // Preserve non-message events that preceded this prompt too. Even the
        // first prompt has a parent (the initial history commit).
        git::revision(&id)?;
        let base = self.git(&["rev-parse", "--verify", &format!("{id}^1")])?;
        let mut origin = format!("Before: {id}");
        for name in ["Provider: ", "Requested-Model: "] {
            if let Some(value) = field(name) {
                origin.push('\n');
                origin.push_str(name);
                origin.push_str(value);
            }
        }
        self.copy_prefix(base.trim(), &origin, None)
    }

    #[expect(
        clippy::disallowed_macros,
        reason = "Private session ID and bounded provenance fields"
    )]
    fn copy_prefix(
        &self,
        revision: &str,
        provenance: &str,
        passage: Option<&super::Source<'_>>,
    ) -> io::Result<String> {
        git::revision(revision)?;
        let project = std::env::current_dir()?;
        let root = sessions(&home(|k| std::env::var_os(k))?)?;
        let parent = self
            .root
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("missing parent session"))?;
        if self.root != checkout(&root, parent)?
            || self.metadata(&self.tip("owner")?)? != owner(parent, &project)
        {
            return Err(invalid("foreign conversation"));
        }
        self.git(&["merge-base", "--is-ancestor", revision, &self.tip("main")?])?;
        let id = format!("{:016x}", git::nonce());
        let pending = root.join(format!(".opening-{id}"));
        let source = self
            .root
            .to_str()
            .ok_or_else(|| invalid("invalid checkout path"))?;
        fs::DirBuilder::new().mode(0o700).create(&pending)?;
        let publish = || -> io::Result<()> {
            let child = Self::create(&pending.join("prime"))?;
            let start = child.tip("main")?;
            // Transfer only reachable history. No alternates or hard links:
            // neither later messages nor parent garbage collection affect it.
            child.git(&[
                "fetch",
                "--quiet",
                "--no-tags",
                "--no-write-fetch-head",
                "--no-auto-maintenance",
                "--",
                source,
                revision,
            ])?;
            child.git(&["read-tree", "-m", "-u", &start, revision])?;
            child.git(&["update-ref", "refs/heads/main", revision, &start])?;
            child.reserve_prefix(&start)?;
            if let Some(system) = self.pinned_system()? {
                child.pin_system(&system)?;
            }
            child.fork("owner", &start)?;
            child.event("owner", &start, &owner(&id, &project))?;
            child.event("main", revision, &format!("Action: Branch conversation\nParent-Session: {parent}\n{provenance}\nOrigin: {revision}"))?;
            if let Some(selection) = passage {
                child.keep(std::slice::from_ref(selection))?;
            }
            fs::rename(&pending, root.join(&id))
        };
        if let Err(e) = publish() {
            let _ = fs::remove_dir_all(&pending);
            return Err(e);
        }
        Ok(id)
    }
}

/// Format one UTC date for a Markdown path. Zero selects the current time.
/// # Errors
/// Propagates clock formatting and process errors.
#[expect(
    clippy::disallowed_methods,
    reason = "One fixed date string per message"
)]
pub fn stamp(at: u64) -> io::Result<String> {
    let mut cmd = std::process::Command::new("/bin/date");
    cmd.arg("-u");
    if at != 0 {
        #[cfg(target_os = "linux")]
        cmd.arg("-d").arg(format!("@{at}"));
        #[cfg(not(target_os = "linux"))]
        cmd.arg("-r").arg(at.to_string());
    }
    let date = cmd.arg("+%Y/%m/%d/%H%M%S").output()?;
    if !date.status.success() {
        return Err(io::Error::other("Cannot date message"));
    }
    Ok(String::from_utf8(date.stdout)
        .map_err(io::Error::other)?
        .trim()
        .into())
}

#[expect(
    clippy::disallowed_macros,
    reason = "One session ID and canonical project"
)]
#[expect(
    clippy::unnecessary_debug_formatting,
    reason = "Escape newlines and distinguish non-UTF8 paths in the owner record"
)]
fn owner(id: &str, project: &Path) -> String {
    format!("Touchstone: {id}\nProject: {:?}", project.as_os_str())
}

/// Reattach only a native session from this project, never a provider import.
/// # Errors
/// Reject missing, substituted or foreign checkouts.
pub fn resume(root: &Path, id: &str, project: &Path) -> io::Result<History> {
    let path = checkout(root, id)?;
    let h = History::open(&path)?;
    if h.metadata(&h.tip("owner")?)? != owner(id, project) {
        return Err(invalid(
            "session belongs to a different project or provider",
        ));
    }
    Ok(h)
}

impl History {
    /// Discover a saved conversation without recovering or changing its checkout.
    /// # Errors
    /// Reject malformed repositories. Foreign projects have no row here.
    pub fn summary(root: &Path, id: &str, project: &Path) -> io::Result<Option<(u64, String)>> {
        let h = Self::checkout(&checkout(root, id)?)?;
        let record = h.git(&["show", "-s", "--format=%B", "refs/heads/owner"])?;
        if record.trim_end().split_once(EVENT).map(|(_, data)| data)
            != Some(owner(id, project).as_str())
        {
            return Ok(None);
        }
        let row = h.git(&[
            "log",
            "-1",
            "--first-parent",
            "--all-match",
            "--grep=^Event: message$",
            "--grep=^Role: user$",
            "--format=%ct %s",
            "refs/heads/main",
        ])?;
        if row.is_empty() {
            return Ok(Some((0, String::from(id))));
        }
        let (at, title) = row
            .trim_end()
            .split_once(' ')
            .ok_or_else(|| invalid("invalid session summary"))?;
        Ok(Some((
            at.parse().map_err(|_| invalid("invalid session time"))?,
            String::from(title.strip_prefix("user · ").unwrap_or(title)),
        )))
    }
}

/// Pair client-visible items with immutable captures across restarts.
/// # Errors
/// Refuse missing item identities.
pub fn item_key(turn: &str, id: &str, phase: &str) -> io::Result<String> {
    use std::fmt::Write as _;
    if id.is_empty() && !matches!(phase, "acknowledged" | "rejected") {
        return Err(io::Error::other("Missing item identity"));
    }
    let mut key = String::from(phase);
    for part in [turn, id] {
        key.push('-');
        for b in part.bytes() {
            write!(key, "{b:02x}").expect("string write");
        }
    }
    Ok(key)
}

fn checkout(root: &Path, id: &str) -> io::Result<PathBuf> {
    if id.len() != 16
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || !root.join(id).symlink_metadata()?.is_dir()
    {
        return Err(invalid("invalid session directory"));
    }
    let path = session(root, id)?;
    if !path.symlink_metadata()?.is_dir() {
        return Err(invalid("invalid checkout"));
    }
    Ok(path)
}

/// Reopen under the turn lock and read owner, instructions and prior
/// messages from one verified snapshot. Replays need only the owner.
/// # Errors
/// Refuse a foreign checkout, concurrent turn or invalid pins.
pub fn resume_turn(
    root: &Path,
    id: &str,
    project: &Path,
    key: &str,
    read: impl FnOnce(&History, Vec<super::Message>, &mut super::Batch) -> io::Result<()>,
) -> io::Result<(History, fs::File, Option<String>)> {
    let h = History::checkout(&checkout(root, id)?)?;
    let lock = h.turn_lock()?;
    let system = h.resume_context(&owner(id, project), key, read)?;
    Ok((h, lock, system))
}
