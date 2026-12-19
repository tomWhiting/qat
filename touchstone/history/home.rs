//! A client supplies the session owner's environment, never its socket path.
#![expect(
    clippy::disallowed_types,
    reason = "A fixed number of home, session and checkout paths per owner"
)]
use super::{History, git, invalid};
use std::ffi::OsString;
use std::fs;
use std::io;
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
