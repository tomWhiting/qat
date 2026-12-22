//! The profile travels only over a private socket on a cold start. Keep no
//! credential file, shell commands, command-line secrets or replay queue.
use crate::{device, endpoint, wire};
use std::{
    env,
    fs::{File, TryLockError},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::unix::{
        fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixStream,
        process::CommandExt,
    },
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) fn builtin(provider: Option<&str>) -> Option<&'static str> {
    if let Some(name) = provider {
        return super::builtin(name).map(|b| b.key);
    }
    match env::var_os("ROOST_PROVIDER") {
        None => Some("codex"),
        Some(p)
            if std::fs::canonicalize(&p).ok()?
                == env::current_exe()
                    .ok()?
                    .canonicalize()
                    .ok()?
                    .with_file_name("roost-claude") =>
        {
            Some("claude")
        }
        _ => None,
    }
}

// Detect accidental reuse with a different launch profile. This comparison
// guards routing mistakes within one OS user, not an authentication token.
#[expect(
    clippy::disallowed_types,
    reason = "one sorted set of process-bounded provider execution settings"
)]
pub(super) fn identity(provider: &str) -> u64 {
    let mut settings: Vec<_> = env::vars_os()
        .filter(|(k, _)| {
            let key = k.to_string_lossy();
            matches!(
                &*key,
                "HOME"
                    | "TOUCHSTONE_HOME"
                    | "XDG_CONFIG_HOME"
                    | "ROOST_IDENTITY"
                    | "LYX_HOME"
                    | "LYX_IDENTITY"
                    | "LYX_AGENT"
                    | "AWS_PROFILE"
                    | "GOOGLE_APPLICATION_CREDENTIALS"
            ) || match provider {
                "touchstone" => {
                    key.starts_with("TOUCHSTONE_")
                        || key == "ROOST_TOUCHSTONE"
                        // The calling terminal's session is not the provider account.
                        || (key.starts_with("CODEX_") && !matches!(&*key,
                            "CODEX_TOOL_CALL_ID" | "CODEX_SESSION_ID" | "CODEX_THREAD_ID"
                            | "CODEX_VERSION" | "CODEX_CI" | "CODEX_APPLY_PATCH_PRESERVE_LINE_ENDINGS"
                            | "CODEX_PERMISSION_PROFILE"))
                        || key.starts_with("CLAUDE_")
                        || key.starts_with("OPENAI_")
                        || key.starts_with("ANTHROPIC_")
                }
                "claude" => {
                    key.starts_with("CLAUDE_")
                        || key.starts_with("ANTHROPIC_")
                        || key.starts_with("ROOST_CLAUDE")
                }
                _ => {
                    key.starts_with("CODEX_")
                        || key.starts_with("OPENAI_")
                        || key == "ROOST_CODEX"
                        || key.starts_with("ROOST_CODEX_")
                }
            }
        })
        .collect();
    settings.sort_unstable();
    let mut key = DefaultHasher::new();
    provider.hash(&mut key);
    settings.hash(&mut key);
    key.finish()
}

pub(crate) fn verify(s: &mut UnixStream, caps: &str) -> io::Result<()> {
    let mut words = caps.split_whitespace();
    if let Some(key @ ("codex" | "claude" | "touchstone")) = words.next()
        && words.any(|s| s == "managed")
    {
        let stamp = identity(key);
        #[expect(clippy::disallowed_methods, reason = "one numeric compatibility check")]
        let _ = wire::request(s, "compatible", 0, &stamp.to_string())?;
    }
    Ok(())
}

pub(super) fn startup_lock(path: &Path) -> io::Result<File> {
    let lock = device::nofollow(&mut File::options())
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(path)?;
    if !lock.metadata()?.is_file() {
        return Err(io::Error::other("invalid startup lock"));
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(TryLockError::Error(e)) => return Err(e),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(_) => return Err(io::Error::other("host startup still in progress")),
        }
    }
}

fn dial(path: &Path, user: u32) -> io::Result<UnixStream> {
    let meta = path.symlink_metadata()?;
    if !meta.file_type().is_socket() || meta.uid() != user {
        return Err(io::Error::other("unsafe device socket"));
    }
    let s = endpoint::dial(path)?;
    let current = path.symlink_metadata()?;
    if current.dev() != meta.dev() || current.ino() != meta.ino() {
        return Err(io::Error::other("device socket changed"));
    }
    Ok(s)
}

#[expect(
    clippy::disallowed_macros,
    reason = "one private launch frame up to the local wire cap"
)]
pub(super) fn start(path: &Path, key: &str) -> io::Result<Option<UnixStream>> {
    let user = device::uid()?;
    let Some(root) = device::directory(user, true)? else {
        return Ok(None);
    };
    let project = env::current_dir()?;
    let address = project.join(path);
    let socket = root.join("daemon.sock");
    if endpoint::short_from(&address, &root)?.as_os_str().len() > 103
        || endpoint::short_from(&socket, &project)?.as_os_str().len() > 103
    {
        eprintln!("Roost device socket path too long. Starting a standalone project host.");
        return Ok(None);
    }
    let mut frame = format!(
        "{key}\0{}\0{}\0",
        identity(key),
        address
            .to_str()
            .ok_or_else(|| io::Error::other("non-UTF8 project"))?
    );
    // A device daemon can outlive a client upgrade. Pass the client's default.
    if key == "codex" && env::var_os("ROOST_CODEX").is_none() {
        frame.push_str("ROOST_CODEX=");
        frame.push_str(crate::model::DEFAULT_CODEX);
        frame.push('\0');
    }
    if key == "touchstone" {
        frame.push_str("ROOST_TOUCHSTONE=");
        frame.push_str(
            super::touchstone()?
                .to_str()
                .ok_or_else(|| io::Error::other("non-UTF8 ts path"))?,
        );
        frame.push('\0');
    }
    for (name, value) in env::vars_os() {
        if name == "ROOST_PROVIDER" || (key == "touchstone" && name == "ROOST_TOUCHSTONE") {
            continue;
        }
        let (Some(k), Some(v)) = (name.to_str(), value.to_str()) else {
            return Err(io::Error::other("non-UTF8 launch environment"));
        };
        frame.push_str(k);
        frame.push('=');
        frame.push_str(v);
        frame.push('\0');
        if frame.len() > wire::LIMIT {
            return Err(io::Error::other("oversize launch environment"));
        }
    }
    let lock = startup_lock(&root.join("daemon.start"))?;
    let mut s = match dial(&socket, user) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            let mut child = Command::new(env::current_exe()?)
                .arg("__device-daemon")
                .current_dir(&root)
                .env_clear()
                .env("ROOST_DEVICE_DIR", &root)
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let until = Instant::now() + Duration::from_secs(3);
            loop {
                if let Ok(s) = dial(&socket, user) {
                    break s;
                }
                if child.try_wait()?.is_some() || Instant::now() >= until {
                    return Err(io::Error::other("device daemon failed to bind"));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Err(e) => return Err(e),
    };
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    let greeting = wire::read(&mut s)?;
    if greeting != "roost-device/1" {
        return Err(io::Error::other("unknown device daemon"));
    }
    drop(lock); // admitted; unrelated projects can now launch concurrently
    wire::write(&s, &frame)?;
    drop(frame);
    let reply = wire::read(&mut s)?;
    // Older v1 daemons reject the new provider or its socket name before
    // launching anything. Leave their live projects alone. Never retry an
    // ambiguous launch, identity rejection or resource limit.
    if key == "touchstone"
        && (reply == "invalid runtime request"
            || (reply == "invalid host address" && path.ends_with("touchstone.sock")))
    {
        return Ok(None);
    }
    if reply != "ready" {
        return Err(io::Error::other(wire::safe(&reply)));
    }
    UnixStream::connect(path).map(Some)
}
