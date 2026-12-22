//! Resolve and pin one destination for CLI, terminal and GUI callers.
mod managed;
use crate::{endpoint, wire};
pub(crate) use managed::verify as verify_identity;
use std::env;
use std::fs::DirBuilder;
use std::io;
use std::os::unix::{
    fs::{DirBuilderExt, MetadataExt},
    net::UnixStream,
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "one local socket path and process UID at startup"
)]
pub fn socket(demo: bool) -> io::Result<PathBuf> {
    let dir = Path::new(".roost");
    match DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let m = dir.symlink_metadata()?;
    let uid = Command::new("/usr/bin/id").arg("-u").output()?;
    if !m.is_dir()
        || m.mode() & 0o077 != 0
        || String::from_utf8_lossy(&uid.stdout).trim() != m.uid().to_string()
    {
        return Err(io::Error::other(
            "expected a private .roost directory owned by this user",
        ));
    }
    Ok(dir.join(if demo { "demo.sock" } else { "host.sock" }))
}

/// Providers with an installed launch route. A custom observer never gains
/// launch rights just because it advertises a matching method.
pub struct Builtin {
    pub key: &'static str,
    pub name: &'static str,
    pub resume_on_send: bool,
    lane: &'static str,
}
pub const BUILTINS: &[Builtin] = &[
    Builtin {
        key: "claude",
        name: "Claude",
        resume_on_send: true,
        lane: "claude.sock",
    },
    Builtin {
        key: "codex",
        name: "Codex",
        resume_on_send: false,
        lane: "codex.sock",
    },
    Builtin {
        key: "touchstone",
        name: "Longhand",
        resume_on_send: false,
        lane: "touchstone.sock",
    },
];
/// The public name changed, not the daemon protocol, sockets or saved sessions.
pub fn display_key(key: &str) -> &str {
    if key == "touchstone" { "longhand" } else { key }
}

pub fn builtin(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|b| b.key == name)
}
pub fn can_route(caps: &str) -> bool {
    let mut words = caps.split_whitespace();
    words.next().and_then(builtin).is_some() && !words.any(|s| s == "observe")
}

// Resolve beside the running binary or its sibling Cargo workspace.
// Never search the caller's project or accidentally launch a PATH utility called ts.
#[expect(
    clippy::disallowed_types,
    reason = "one executable path per cold launch"
)]
pub fn touchstone() -> io::Result<PathBuf> {
    let invalid = || {
        io::Error::other(
            "Build touchstone-tools alongside Roost or set ROOST_TOUCHSTONE to the absolute longhand binary",
        )
    };
    let path = if let Some(explicit) = env::var_os("ROOST_TOUCHSTONE") {
        PathBuf::from(explicit)
    } else {
        let exe = env::current_exe()?.canonicalize()?;
        for name in ["roost-longhand", "roost-touchstone"] {
            let sibling = exe.with_file_name(name);
            if !sibling.is_file() {
                continue;
            }
            // Resolve a versioned install once. A warm host must launch
            // inference children speaking the same protocol after an update.
            return sibling.canonicalize();
        }
        let profile = exe.parent().and_then(Path::file_name).ok_or_else(invalid)?;
        let project = exe
            .ancestors()
            .nth(3)
            .filter(|p| p.ends_with("roost"))
            .ok_or_else(invalid)?;
        if !exe.ends_with(Path::new("target").join(profile).join("roost")) {
            return Err(invalid());
        }
        let target = project
            .with_file_name("touchstone")
            .join("target")
            .join(profile);
        let preferred = target.join("longhand");
        if preferred.is_file() {
            preferred
        } else {
            target.join("ts")
        }
    };
    if !path.is_absolute() || !path.is_file() {
        return Err(invalid());
    }
    Ok(path)
}

/// A project host must check the same client identity as a device runtime.
pub fn local_touchstone() -> io::Result<(Command, u64)> {
    let ts = touchstone()?;
    let mut cmd = Command::new(&ts);
    cmd.arg("--stdio")
        .envs(env::vars_os())
        .env("ROOST_PROVIDER", &ts)
        .env("ROOST_TOUCHSTONE", &ts);
    Ok((cmd, managed::identity("touchstone")))
}

fn start(path: &Path, demo: bool, count: &str, provider: Option<&str>) -> io::Result<UnixStream> {
    if let Ok(s) = UnixStream::connect(path) {
        return Ok(s);
    }
    if !demo
        && let Some(key) = managed::builtin(provider)
        && let Some(conn) = managed::start(path, key)?
    {
        return Ok(conn);
    }
    let mut cmd = Command::new(env::current_exe()?);
    let mut argument = count;
    match provider {
        Some("touchstone") => {
            touchstone()?;
            argument = "touchstone";
        }
        Some("claude") => {
            let adapter = env::current_exe()?
                .canonicalize()?
                .with_file_name("roost-claude");
            if !adapter.is_file() {
                return Err(io::Error::other(
                    "build roost-plugins alongside roost for Claude",
                ));
            }
            cmd.env("ROOST_PROVIDER", adapter);
        }
        Some("codex") => {
            cmd.env_remove("ROOST_PROVIDER");
        }
        _ => {}
    }
    if demo {
        cmd.arg("--demo");
    }
    let mut child = cmd
        .arg("--lane")
        .arg(path.file_name().unwrap())
        .args(["serve", argument])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        if let Ok(s) = UnixStream::connect(path) {
            return Ok(s);
        }
        if child.try_wait()?.is_some() {
            return Err(io::Error::other(
                "host could not start. Run serve in the foreground for diagnostics",
            ));
        }
        if Instant::now() > until {
            return Err(io::Error::other(
                "host still starting. Try attach or check serve",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "one project address and one bounded provider greeting"
)]
pub fn connect(
    mut path: PathBuf,
    op: &str,
    count: &str,
    demo: bool,
    requested: Option<&str>,
    pin: Option<endpoint::Endpoint>,
) -> io::Result<(PathBuf, UnixStream)> {
    // Resolve and start under one project lock, including competing first
    // launches from different providers. Never replace the primary host.
    let autostart = pin.is_none()
        && matches!(
            op,
            "" | "demo"
                | "start"
                | "new"
                | "ask"
                | "open"
                | "observe"
                | "browse"
                | "route"
                | "sessions"
                | "recent"
                | "resume"
                | "restore"
        );
    let guard = if autostart {
        Some(managed::startup_lock(&path.with_extension("start"))?)
    } else {
        None
    };
    if let Some(want) = requested {
        let other = path.with_file_name(
            builtin(want)
                .ok_or_else(|| io::Error::other("unknown provider"))?
                .lane,
        );
        let alternate = if let Ok(mut existing) = UnixStream::connect(&path) {
            existing.set_read_timeout(Some(Duration::from_secs(3)))?;
            let caps = wire::request(&mut existing, "capabilities", 0, "")?;
            if caps.split_whitespace().any(|s| s == "observe") {
                return Err(io::Error::other("read-only observer"));
            }
            caps.split_whitespace().next() != Some(want)
        } else {
            UnixStream::connect(&other).is_ok()
        };
        if alternate {
            path = other;
        }
    } else if !demo
        && pin.is_none()
        && (autostart || matches!(op, "list" | "capabilities"))
        && env::var_os("ROOST_PROVIDER").is_none()
        && UnixStream::connect(&path).is_err()
    {
        let other = path.with_file_name("codex.sock");
        if UnixStream::connect(&other).is_ok() {
            path = other;
        }
    }
    let pinned = pin.is_some();
    let mut conn = if let Some(pin) = pin {
        path = pin.path();
        pin.connect()?
    } else if autostart {
        start(&path, demo, count, requested)?
    } else {
        UnixStream::connect(&path)
            .map_err(|_| io::Error::other("no host in this directory. Run start first"))?
    };
    drop(guard);
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    conn.set_write_timeout(Some(Duration::from_secs(5)))?;
    if !pinned && !demo {
        let caps = wire::request(&mut conn, "capabilities", 0, "")?;
        verify_identity(&mut conn, &caps)?;
        if let Some(expected) = requested {
            let actual = caps.split_whitespace().next().unwrap_or("unknown");
            if actual != expected || caps.split_whitespace().skip(1).any(|s| s == "observe") {
                return Err(io::Error::other(format!(
                    "Expected {expected}, found {actual}. No action sent. Refresh Device sessions."
                )));
            }
        }
    }
    Ok((path, conn))
}

/// Only this project's known lanes. No registry scan and no automatic launch.
#[expect(
    clippy::disallowed_types,
    reason = "one primary address and one per built-in lane"
)]
pub fn current() -> io::Result<Vec<endpoint::Endpoint>> {
    let mut hosts = Vec::new();
    if Path::new(".roost").try_exists()? {
        let primary = socket(false)?;
        for path in std::iter::once(primary.clone())
            .chain(BUILTINS.iter().map(|b| primary.with_file_name(b.lane)))
        {
            match endpoint::Endpoint::local(&path) {
                Ok(host) => hosts.push(host),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(hosts)
}
