//! Per-user discovery. A locked record names one socket generation. Rosters
//! come only from live connections, never from the registry or a transcript.
use crate::{
    json::{Json, quote},
    wire,
};
use std::{
    env,
    fs::{self, DirBuilder, File, Metadata, TryLockError},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

pub fn parse(text: &str) -> Option<lodestone_json::Value<'_>> {
    harness_wire::object(text.trim()).ok()
}

pub(crate) fn nofollow(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    // O_NOFOLLOW | O_NONBLOCK, as in the bounded Claude metadata reader.
    #[cfg(target_os = "macos")]
    options.custom_flags(0x100 | 0x4);
    #[cfg(target_os = "linux")]
    options.custom_flags(0o400000 | 0o4000);
    options
}

pub(crate) fn uid() -> io::Result<u32> {
    let id = Command::new("/usr/bin/id").arg("-u").output()?;
    if id.status.success()
        && let Ok(uid) = std::str::from_utf8(&id.stdout).unwrap_or("").trim().parse()
    {
        return Ok(uid);
    }
    Err(io::Error::other("cannot identify local user"))
}

pub(crate) fn private(dir: &Path, user: u32, create: bool) -> io::Result<()> {
    if !dir.is_absolute() {
        return Err(io::Error::other("expected absolute directory"));
    }
    if create {
        let parent = dir
            .parent()
            .ok_or_else(|| io::Error::other("missing registry parent"))?;
        if parent.canonicalize()? != parent {
            return Err(io::Error::other("redirected registry parent"));
        }
        if let Err(e) = DirBuilder::new().mode(0o700).create(dir)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e);
        }
    }
    let m = dir.symlink_metadata()?;
    if !m.is_dir() || m.uid() != user || m.mode() & 0o077 != 0 || dir.canonicalize()? != dir {
        return Err(io::Error::other("expected private, owned directory"));
    }
    Ok(())
}

#[expect(
    clippy::disallowed_types,
    reason = "one registry path from the process environment"
)]
pub(crate) fn directory(user: u32, create: bool) -> io::Result<Option<PathBuf>> {
    let dir = match env::var_os("ROOST_DEVICE_DIR") {
        Some(s) if s.is_empty() => return Ok(None),
        Some(s) => PathBuf::from(s),
        None => {
            let Some(home) = env::var_os("HOME") else {
                return Ok(None);
            };
            let base = Path::new(&home).join(".roost");
            private(&base, user, create)?;
            base.join("devices")
        }
    };
    private(&dir, user, create)?;
    Ok(Some(dir))
}

fn utf8(path: &Path) -> io::Result<&str> {
    path.to_str()
        .filter(|s| s.len() <= 4096 && !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("invalid host path"))
}

fn socket(path: &Path, user: u32) -> io::Result<Metadata> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing host directory"))?;
    if !path.is_absolute()
        || dir.file_name().is_none_or(|s| s != ".roost")
        || !matches!(
            path.file_name().and_then(|s| s.to_str()),
            Some("host.sock" | "claude.sock" | "codex.sock" | "touchstone.sock")
        )
    {
        return Err(io::Error::other("not a Roost host socket"));
    }
    private(dir, user, false)?;
    let m = path.symlink_metadata()?;
    if !m.file_type().is_socket() || m.uid() != user {
        return Err(io::Error::other("expected owned socket"));
    }
    Ok(m)
}

fn generation(m: &Metadata) -> (u64, u64, i64, i64) {
    (m.dev(), m.ino(), m.ctime(), m.ctime_nsec())
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one filename of four numeric components"
)]
fn filename(m: &Metadata) -> String {
    let (dev, ino, sec, ns) = generation(m);
    format!("roost-{dev}-{ino}-{sec}-{ns}.live")
}

#[expect(
    clippy::disallowed_types,
    reason = "one locked private marker per running host"
)]
pub struct Registration {
    path: PathBuf,
    marker: File,
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let (Ok(open), Ok(current)) = (self.marker.metadata(), self.path.symlink_metadata())
            && current.is_file()
            && open.dev() == current.dev()
            && open.ino() == current.ino()
            && let Some(dir) = self.path.parent()
            && private(dir, open.uid(), false).is_ok()
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub fn register(path: &Path, provider: &str) -> io::Result<Registration> {
    let builtin = match (provider, env::var_os("ROOST_PROVIDER")) {
        ("codex", None) => true,
        ("touchstone", Some(p)) => env::var_os("ROOST_TOUCHSTONE") == Some(p),
        ("claude", Some(p)) => {
            fs::canonicalize(p)?
                == env::current_exe()?
                    .canonicalize()?
                    .with_file_name("roost-claude")
        }
        _ => false,
    };
    if !builtin {
        return Err(io::Error::other("unregistered provider"));
    }
    let cwd = env::current_dir()?;
    let path = cwd.join(path);
    if path.parent() != Some(cwd.join(".roost").as_path()) {
        return Err(io::Error::other("foreign host path"));
    }
    register_runtime(&path, provider)
}

/// The managed launcher has already fixed the executable and checked the project.
pub fn register_runtime(path: &Path, provider: &str) -> io::Result<Registration> {
    let user = uid()?;
    let meta = socket(path, user)?;
    let name = utf8(path)?;
    let root =
        directory(user, true)?.ok_or_else(|| io::Error::other("device registry disabled"))?;
    let path = root.join(filename(&meta));
    let marker = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)?;
    let mut entry = Registration { path, marker };
    entry.marker.try_lock()?;
    write!(entry.marker, "roost-device-v1\n{provider}\n{name}")?;
    Ok(entry)
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one host roster bounded by the local frame limit"
)]
fn roster(
    path: &Path,
    conn: &mut UnixStream,
    meta: &Metadata,
    expected: Option<&str>,
) -> io::Result<String> {
    let reply = wire::request(conn, "list", 0, "--json")?;
    let row = harness_wire::object(&reply).map_err(io::Error::other)?;
    let provider = row.text("provider");
    let slots = row
        .get("slots")
        .filter(|v| {
            v.raw().starts_with(b"[")
                && (provider == "touchstone" || v.children().take(129).count() <= 128)
        })
        .ok_or_else(|| io::Error::other("invalid host slots"))?;
    if crate::launch::builtin(&provider).is_none()
        || expected.is_some_and(|name| name != provider)
        || generation(&socket(path, meta.uid())?) != generation(meta)
    {
        return Err(io::Error::other("host changed"));
    }
    let cwd = path
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("missing project"))?;
    Ok(format!(
        r#"{{"path":{},"cwd":{},"stamp":"{}","provider":{},"slots":{},"offline":{}}}"#,
        quote(utf8(path)?),
        quote(utf8(cwd)?),
        crate::endpoint::Endpoint::generation(meta),
        quote(&provider),
        harness_wire::token(slots),
        quote(&row.text("offline"))
    ))
}

#[expect(
    clippy::disallowed_types,
    reason = "one validated socket and bounded host roster"
)]
pub fn describe(path: &Path, conn: &mut UnixStream) -> io::Result<String> {
    let path = env::current_dir()?.join(path);
    let meta = socket(&path, uid()?)?;
    roster(&path, conn, &meta, None)
}

/// Hand a trusted launcher the endpoint chosen by the CLI. The caller checks
/// both this generation and the process on its own connection before use.
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one process identity and a validated local endpoint"
)]
pub fn started(path: &Path, conn: &mut UnixStream) -> io::Result<String> {
    let endpoint = crate::endpoint::Endpoint::local(path)?;
    let reply = wire::request(conn, "start", 0, "")?;
    let pid = reply
        .strip_prefix("host ")
        .and_then(|line| line.split_whitespace().next())
        .and_then(|id| id.parse::<u32>().ok())
        .filter(|id| *id > 0)
        .ok_or_else(|| io::Error::other("missing host PID"))?;
    if endpoint.stamp != crate::endpoint::Endpoint::stamp(path)? {
        return Err(io::Error::other("host changed during launch"));
    }
    Ok(format!(
        r#"{{"path":{},"cwd":{},"stamp":{},"pid":{pid}}}"#,
        quote(utf8(&endpoint.cwd.join(path))?),
        quote(utf8(&endpoint.cwd)?),
        quote(&endpoint.stamp)
    ))
}

#[expect(
    clippy::disallowed_types,
    reason = "one bounded record and one live roster at a time"
)]
fn lookup(path: PathBuf, user: u32) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let mut parts = name
        .strip_prefix("roost-")?
        .strip_suffix(".live")?
        .split('-');
    if !(0..4).all(|_| parts.next().is_some_and(|s| s.parse::<u64>().is_ok()))
        || parts.next().is_some()
    {
        return None;
    }
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() || m.uid() != user || m.mode() & 0o077 != 0 || m.nlink() != 1 || m.len() > 4128
    {
        return None;
    }
    let mut options = File::options();
    options.read(true);
    let marker = nofollow(&mut options).open(&path).ok()?;
    let opened = marker.metadata().ok()?;
    if (opened.dev(), opened.ino()) != (m.dev(), m.ino()) {
        return None;
    }
    let mut data = String::new();
    (&marker).take(4129).read_to_string(&mut data).ok()?;
    let (provider, address) = data.strip_prefix("roost-device-v1\n")?.split_once('\n')?;
    let address = Path::new(address);
    if crate::launch::builtin(provider).is_none()
        || !address.is_absolute()
        || utf8(address).is_err()
    {
        return None;
    }
    match marker.try_lock_shared() {
        Ok(()) => {
            // A crashed host left a complete marker. Only remove our own record.
            drop(Registration { path, marker });
            return None;
        }
        Err(TryLockError::WouldBlock) => {}
        Err(_) => return None,
    }
    let meta = socket(address, user).ok()?;
    if filename(&meta) != name {
        return None;
    }
    let mut conn = crate::endpoint::dial(address).ok()?;
    let timeout = Some(Duration::from_millis(150));
    conn.set_read_timeout(timeout).ok()?;
    conn.set_write_timeout(timeout).ok()?;
    let caps = wire::request(&mut conn, "capabilities", 0, "").ok()?;
    crate::launch::verify_identity(&mut conn, &caps).ok()?;
    roster(address, &mut conn, &meta, Some(provider)).ok()
}

#[expect(
    clippy::disallowed_types,
    reason = "one live device snapshot up to the local wire limit"
)]
pub fn list() -> io::Result<String> {
    let user = uid()?;
    let dir = match directory(user, false) {
        Ok(path) => path,
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut out = String::from(r#"{"hosts":["#);
    if let Some(dir) = dir {
        let until = Instant::now() + Duration::from_secs(2);
        for entry in fs::read_dir(dir)?.take(256).flatten() {
            if Instant::now() >= until {
                break;
            }
            if let Some(host) = lookup(entry.path(), user) {
                if out.len() + host.len() + 3 > wire::LIMIT {
                    break;
                }
                if !out.ends_with('[') {
                    out.push(',');
                }
                out.push_str(&host);
            }
        }
    }
    out.push_str("]}");
    Ok(out)
}

/// A managed daemon starts with the private registry as its own cwd.
/// Project runtimes always pass their cwd explicitly.
pub fn check_root() -> io::Result<()> {
    let cwd = env::current_dir()?;
    if directory(uid()?, false)?.as_deref() != Some(cwd.as_path()) {
        return Err(io::Error::other("device registry changed"));
    }
    Ok(())
}

#[expect(
    clippy::disallowed_types,
    reason = "one private project endpoint per admitted runtime"
)]
pub fn project(path: &Path) -> io::Result<PathBuf> {
    utf8(path)?;
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing project"))?;
    if dir.file_name().is_none_or(|s| s != ".roost")
        || !matches!(
            path.file_name().and_then(|s| s.to_str()),
            Some("host.sock" | "claude.sock" | "codex.sock" | "touchstone.sock")
        )
    {
        return Err(io::Error::other("invalid host address"));
    }
    private(dir, uid()?, false)?;
    crate::endpoint::short(path)
}
